import AppKit
import DriftCore

/// What a feature's panel shows, drawn: a row for each item of a list,
/// or a text.
///
/// Clicking a row selects it. With the keyboard, the arrows move,
/// Return chooses the row, which is told to the feature, and Escape
/// gives the editor the keyboard. A double click chooses too.
///
/// It is as tall as what it shows, and is meant to sit in a scroll view.
@MainActor
public final class FeatureListView: NSView {
    /// How tall a row is.
    static let rowHeight: CGFloat = 24
    /// Space above the first row, and above a text.
    private static let top: CGFloat = 4
    /// Space beside the words.
    private static let edge: CGFloat = 12

    /// What is shown, and which row is selected.
    public var shown = FeatureList() {
        didSet { fit() }
    }

    public var theme: EditorTheme {
        // Its rows and words are as big as the look's size makes them.
        didSet { fit() }
    }

    /// How tall a row is, the space above the first, and beside the
    /// words, at the look's size.
    private var rowHeight: CGFloat { theme.scaled(Self.rowHeight) }
    private var top: CGFloat { theme.scaled(Self.top) }
    private var edge: CGFloat { theme.scaled(Self.edge) }

    /// A row was chosen.
    var onChoose: ((Features.Item) -> Void)?
    /// Give the editor the keyboard.
    var onLeave: (() -> Void)?

    public init(theme: EditorTheme) {
        self.theme = theme
        super.init(frame: .zero)
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override public var isFlipped: Bool { true }
    override public var acceptsFirstResponder: Bool { true }

    // MARK: Where things are

    /// A text panel's words, as they are drawn: wrapped at words.
    private var words: NSAttributedString {
        NSAttributedString(string: shown.text, attributes: [
            .font: theme.mono(12), .foregroundColor: theme.text.withAlphaComponent(0.9),
        ])
    }

    /// How wide the words of a text may be.
    private var textWidth: CGFloat {
        max(0, bounds.width - 2 * edge)
    }

    /// How tall a text is, wrapped to this view's width.
    var textHeight: CGFloat {
        guard !shown.text.isEmpty else { return 0 }
        let size = NSSize(width: textWidth, height: .greatestFiniteMagnitude)
        return ceil(words.boundingRect(with: size, options: [.usesLineFragmentOrigin, .usesFontLeading]).height)
    }

    /// Makes the view as tall as what it shows, and at least as tall as
    /// the scroll view it is in.
    private func fit() {
        let wanted = 2 * top + max(textHeight, CGFloat(shown.items.count) * rowHeight)
        let height = max(wanted, enclosingScrollView?.contentSize.height ?? 0)
        if frame.height != height { setFrameSize(NSSize(width: frame.width, height: height)) }
        needsDisplay = true
    }

    override public func viewDidMoveToSuperview() {
        super.viewDidMoveToSuperview()
        fit()
    }

    override public func resize(withOldSuperviewSize oldSize: NSSize) {
        super.resize(withOldSuperviewSize: oldSize)
        // A text is as tall as its width makes it.
        fit()
    }

    override public func becomeFirstResponder() -> Bool {
        needsDisplay = true
        return true
    }

    override public func resignFirstResponder() -> Bool {
        needsDisplay = true
        return true
    }

    /// Where row number `index` is, in this view.
    func lineFrame(_ index: Int) -> CGRect {
        let tall = shown.items.indices.contains(index) ? rowHeight : 0
        return CGRect(x: 0, y: top + CGFloat(max(0, index)) * rowHeight, width: bounds.width, height: tall)
    }

    private func row(at point: CGPoint) -> Int? {
        shown.items.indices.first { lineFrame($0).contains(CGPoint(x: bounds.midX, y: point.y)) }
    }

    // MARK: Acting

    /// What a click at `point` does: selects the row there.
    func click(at point: CGPoint) {
        guard let row = row(at: point) else { return }
        select(row)
    }

    /// Selects row `index`.
    func select(_ index: Int) {
        shown.select(index)
        scrollToVisible(lineFrame(shown.selection))
    }

    /// Moves the selection as an arrow key would.
    func move(by delta: Int) {
        select(shown.selection + delta)
    }

    /// What Return does: chooses the selected row.
    func chooseSelected() {
        guard let item = shown.selected else { return }
        onChoose?(item)
    }

    override public func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        let point = convert(event.locationInWindow, from: nil)
        click(at: point)
        if event.clickCount == 2, row(at: point) != nil { chooseSelected() }
    }

    override public func acceptsFirstMouse(for _: NSEvent?) -> Bool { true }

    override public func keyDown(with event: NSEvent) {
        switch event.specialKey {
        case .upArrow: move(by: -1)
        case .downArrow: move(by: 1)
        case .carriageReturn, .enter: chooseSelected()
        default:
            if event.keyCode == 53 {
                onLeave?()
            } else {
                super.keyDown(with: event)
            }
        }
    }

    // MARK: Drawing

    override public func draw(_ dirty: NSRect) {
        if !shown.text.isEmpty {
            words.draw(
                with: CGRect(x: edge, y: top, width: textWidth, height: textHeight),
                options: [.usesLineFragmentOrigin, .usesFontLeading]
            )
            return
        }
        let focused = window?.firstResponder === self
        let cutAtItsEnd = NSMutableParagraphStyle()
        cutAtItsEnd.lineBreakMode = .byTruncatingTail
        func text(_ string: String, _ size: CGFloat, _ color: NSColor) -> NSAttributedString {
            NSAttributedString(string: string, attributes: [
                .font: theme.mono(size), .foregroundColor: color, .paragraphStyle: cutAtItsEnd,
            ])
        }
        let scale = theme.scale
        for (index, item) in shown.items.enumerated() {
            let frame = lineFrame(index)
            guard frame.intersects(dirty) else { continue }
            if index == shown.selection {
                let pill = NSBezierPath(roundedRect: frame.insetBy(dx: 5 * scale, dy: 1), xRadius: 5 * scale, yRadius: 5 * scale)
                theme.text.withAlphaComponent(focused ? 0.16 : 0.09).setFill()
                pill.fill()
            }
            // What the row says, and at its end what the feature says
            // of it. Each is one line, and gives way to the other as a
            // row of the palette does.
            let title = text(item.title, 12, theme.text.withAlphaComponent(0.92))
            let detail = text(item.detail, 11, theme.statusText)
            let room = frame.width - 2 * edge
            let shared = PaletteRow.share(title: ceil(title.size().width), detail: ceil(detail.size().width), of: room)
            let height = title.size().height
            let y = frame.minY + (frame.height - height) / 2
            title.draw(in: CGRect(x: edge, y: y, width: shared.title, height: height))
            detail.draw(in: CGRect(x: frame.maxX - edge - shared.detail, y: y + scale, width: shared.detail, height: height))
        }
    }
}

/// A feature's panel: down the left of a window, in the tree's place.
/// What the panel is called, and what it shows.
///
/// What it shows is the feature's to say, and the window's to bring.
@MainActor
public final class FeaturePanelView: NSView {
    /// What the panel is called.
    public let titleLabel = NSTextField(labelWithString: "")
    /// What it shows.
    public let list: FeatureListView
    private let scroll = NSScrollView()

    public var theme: EditorTheme {
        didSet {
            list.theme = theme
            restyleTitle()
            needsDisplay = true
        }
    }

    /// How tall the title is, which the look says.
    private var titleHeight: NSLayoutConstraint?

    private func restyleTitle() {
        titleLabel.font = theme.mono(11)
        titleLabel.textColor = theme.statusText
        titleHeight?.constant = theme.scaled(14)
    }

    public init(theme: EditorTheme) {
        self.theme = theme
        list = FeatureListView(theme: theme)
        super.init(frame: .zero)

        titleLabel.lineBreakMode = .byTruncatingTail
        titleLabel.translatesAutoresizingMaskIntoConstraints = false
        titleLabel.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

        list.autoresizingMask = [.width]
        scroll.documentView = list
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.scrollerStyle = .overlay
        scroll.translatesAutoresizingMaskIntoConstraints = false

        for view in [titleLabel, scroll] { addSubview(view) }
        let edge: CGFloat = 10
        let titleHeight = titleLabel.heightAnchor.constraint(equalToConstant: 14)
        self.titleHeight = titleHeight
        restyleTitle()
        NSLayoutConstraint.activate([
            titleLabel.topAnchor.constraint(equalTo: topAnchor, constant: 10),
            titleLabel.leadingAnchor.constraint(equalTo: leadingAnchor, constant: edge + 2),
            titleLabel.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -edge),
            titleHeight,

            scroll.topAnchor.constraint(equalTo: titleLabel.bottomAnchor, constant: 6),
            scroll.leadingAnchor.constraint(equalTo: leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -1),
            scroll.bottomAnchor.constraint(equalTo: bottomAnchor),
        ])
        // A panel with no width yet must not show its insides.
        clipsToBounds = true
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override public func draw(_ dirty: NSRect) {
        // The line between the panel and the panes.
        theme.divider.withAlphaComponent(0.6).setFill()
        NSRect(x: bounds.maxX - 1, y: dirty.minY, width: 1, height: dirty.height).fill()
    }

    /// Shows `panel` as it is now. Nil is no panel.
    func show(_ panel: Features.Panel?) {
        titleLabel.stringValue = panel?.title ?? ""
        list.shown.show(panel)
    }
}
