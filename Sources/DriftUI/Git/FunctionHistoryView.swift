import AppKit
import DriftCore

// A function's history, drawn: one version of it at a time, chosen
// along a slider whose left end is the oldest and right end the newest.

/// The lines of the version a function's history is on, each with its
/// number in the file it was in then; a line that version wrote has a
/// bar beside it and is tinted. The lines are colored as the editor
/// colors their language, in the look's font and colors.
///
/// The left and right arrows move the slider a version back and on,
/// Space shows the version's commit, and Return goes to the function as
/// it is now in the editor.
@MainActor
public final class FunctionHistoryView: GitRowsView {
    public var history = FunctionHistory(name: "", newestFirst: []) {
        didSet { fit() }
    }

    /// Move the slider by so many versions.
    var onMove: ((Int) -> Void)?
    /// Show a commit.
    var onShowCommit: ((String) -> Void)?
    /// Go to the function in the editor.
    var onGo: (() -> Void)?

    private var lines: [Git.VersionLine] { history.shown?.lines ?? [] }

    override var rowCount: Int { lines.count }

    private var numberEnd: CGFloat { theme.scaled(14) + width(of: 5) }
    private var textStart: CGFloat { numberEnd + theme.scaled(14) }

    override var wantedWidth: CGFloat {
        textStart + width(of: lines.map(\.text.utf16.count).max() ?? 0) + theme.scaled(24)
    }

    override public func mouseDown(with _: NSEvent) {
        window?.makeFirstResponder(self)
    }

    override public func keyDown(with event: NSEvent) {
        switch event.specialKey {
        case .leftArrow: onMove?(-1)
        case .rightArrow: onMove?(1)
        case .carriageReturn, .enter: onGo?()
        default:
            if event.charactersIgnoringModifiers == " " {
                if let commit = history.shown?.commit { onShowCommit?(commit.id) }
            } else if !tookKey(event) {
                super.keyDown(with: event)
            }
        }
    }

    override func drawRow(_ index: Int, in frame: CGRect) {
        guard let version = history.shown, lines.indices.contains(index) else { return }
        let line = lines[index]
        if line.came {
            let came = color(of: .added)
            came.withAlphaComponent(0.12).setFill()
            frame.fill()
            came.setFill()
            CGRect(x: 0, y: frame.minY, width: theme.scaled(3), height: frame.height).fill()
        }
        let number = NSAttributedString(
            string: "\(Int(version.line) + index + 1)", attributes: [.font: font, .foregroundColor: theme.lineNumber]
        )
        let size = number.size()
        number.draw(at: CGPoint(x: numberEnd - size.width, y: frame.midY - size.height / 2))
        let text = styled(index)
        let height = text.size().height
        text.draw(at: CGPoint(x: textStart, y: frame.midY - height / 2))
    }

    /// Line `index` of the version shown as it is drawn: in the look's
    /// font, colored as the editor colors its language, and slanted
    /// where the look slants a role.
    func styled(_ index: Int) -> NSAttributedString {
        guard lines.indices.contains(index) else { return NSAttributedString() }
        let text = NSMutableAttributedString(string: lines[index].text, attributes: [
            .font: font, .foregroundColor: theme.text,
        ])
        let slanted = EditorTheme.slanted(font as CTFont) as NSFont
        for stretch in history.colors(of: index)
            where stretch.range.upperBound <= text.length && theme.syntax.indices.contains(stretch.role.number) {
            text.addAttribute(.foregroundColor, value: theme.syntax[stretch.role.number], range: NSRange(stretch.range))
            if theme.slanted.contains(stretch.role) { text.addAttribute(.font, value: slanted, range: NSRange(stretch.range)) }
        }
        return text
    }
}

/// A function's history in a window: the slider across the top, what
/// the version it is on is under that (its commit, who made it and
/// when, and what it did), and the version's lines under those.
@MainActor
public final class FunctionHistoryPane: NSView {
    public let slider = NSSlider()
    public let countLabel = NSTextField(labelWithString: "")
    public let titleLabel = NSTextField(labelWithString: "")
    public let detailLabel = NSTextField(labelWithString: "")
    public let rows: FunctionHistoryView
    private let scroll = NSScrollView()

    public var theme: EditorTheme {
        didSet { look() }
    }

    /// The history shown. Setting it, or moving along it, shows the
    /// version it is on.
    public var history: FunctionHistory {
        get { rows.history }
        set {
            rows.history = newValue
            show()
        }
    }

    public init(theme: EditorTheme) {
        self.theme = theme
        rows = FunctionHistoryView(theme: theme)
        super.init(frame: .zero)
        slider.target = self
        slider.action = #selector(slid(_:))
        slider.isContinuous = true
        slider.allowsTickMarkValuesOnly = true
        slider.controlSize = .small
        rows.autoresizingMask = [.width]
        rows.onMove = { [weak self] delta in self?.step(by: delta) }
        scroll.documentView = rows
        scroll.hasVerticalScroller = true
        scroll.hasHorizontalScroller = true
        scroll.autohidesScrollers = true
        scroll.scrollerStyle = .overlay
        scroll.drawsBackground = true
        for label in [countLabel, titleLabel, detailLabel] {
            label.lineBreakMode = .byTruncatingTail
            label.cell?.usesSingleLineMode = true
        }
        countLabel.alignment = .right
        for view in [slider, countLabel, titleLabel, detailLabel, scroll] as [NSView] { addSubview(view) }
        look()
        show()
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override public var isFlipped: Bool { true }

    /// How tall the slider and the two lines under it are together.
    private var headerHeight: CGFloat { theme.scaled(78) }

    private func look() {
        let background = theme.background.withAlphaComponent(1)
        scroll.backgroundColor = background
        rows.theme = theme
        titleLabel.font = theme.mono(12)
        titleLabel.textColor = theme.text
        for label in [countLabel, detailLabel] {
            label.font = theme.mono(11)
            label.textColor = theme.statusText
        }
        needsLayout = true
        needsDisplay = true
    }

    override public func draw(_ dirty: NSRect) {
        theme.background.withAlphaComponent(1).setFill()
        dirty.fill()
        theme.divider.withAlphaComponent(0.6).setFill()
        CGRect(x: 0, y: headerHeight - 1, width: bounds.width, height: 1).fill()
    }

    override public func layout() {
        super.layout()
        let pad = theme.scaled(12)
        let counted = theme.scaled(96)
        slider.frame = CGRect(x: pad, y: theme.scaled(8), width: max(bounds.width - 3 * pad - counted, 0), height: theme.scaled(22))
        countLabel.frame = CGRect(x: bounds.width - pad - counted, y: theme.scaled(11), width: counted, height: theme.scaled(16))
        titleLabel.frame = CGRect(x: pad, y: theme.scaled(34), width: max(bounds.width - 2 * pad, 0), height: theme.scaled(18))
        detailLabel.frame = CGRect(x: pad, y: theme.scaled(54), width: max(bounds.width - 2 * pad, 0), height: theme.scaled(16))
        scroll.frame = CGRect(x: 0, y: headerHeight, width: bounds.width, height: max(bounds.height - headerHeight, 0))
        rows.fit()
    }

    /// Puts the slider and the lines under it where the history is.
    private func show() {
        let history = rows.history
        let count = history.versions.count
        // A slider of one place has nowhere to go.
        slider.isEnabled = count > 1
        slider.minValue = 0
        slider.maxValue = Double(max(count - 1, 1))
        slider.numberOfTickMarks = max(count, 2)
        slider.integerValue = count > 1 ? history.position : 1
        countLabel.stringValue = history.count
        titleLabel.stringValue = history.title()
        detailLabel.stringValue = history.detail
        rows.fit()
        rows.scroll(.zero)
        rows.needsDisplay = true
    }

    /// Moves along the history by `delta` versions.
    public func step(by delta: Int) {
        var moved = history
        if moved.move(by: delta) { history = moved }
    }

    @objc private func slid(_: Any?) {
        var moved = history
        moved.position = slider.integerValue
        if moved != history { history = moved }
    }
}
