import AppKit
import DriftCore

/// What a search found, drawn: a row for each file with matches and,
/// under it, a row for each match, with the match picked out and, when
/// there is a replacement, what it would become beside it.
///
/// The arrows move through it and each match they land on is shown in
/// the editor; Return opens it. Clicking a file's row puts its matches
/// away or brings them back.
///
/// It is as tall as its rows, and is meant to sit in a scroll view.
@MainActor
public final class SearchResultsView: NSView {
    static let rowHeight: CGFloat = 20
    /// Space above the first row.
    private static let top: CGFloat = 4
    /// Where a match's line number ends: the numbers are in a column,
    /// set against its right side.
    private static let numberEnd: CGFloat = 46
    /// Where a match's line starts.
    private static let indent: CGFloat = 54

    /// The rows, and which is selected.
    public var results = SearchResults() {
        didSet { fit() }
    }

    public var theme: EditorTheme {
        didSet { needsDisplay = true }
    }

    /// The selection came to a match: show it, and leave the keyboard
    /// here.
    var onPreview: ((String, SearchHit) -> Void)?
    /// A match was chosen: open its file and put the keyboard in it.
    var onOpen: ((String, SearchHit) -> Void)?
    /// Escape: the keyboard goes back to the editor.
    var onLeave: (() -> Void)?

    public init(theme: EditorTheme) {
        self.theme = theme
        super.init(frame: .zero)
        setAccessibilityLabel("Search results")
    }

    @available(*, unavailable)
    public required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override public var isFlipped: Bool { true }
    override public var acceptsFirstResponder: Bool { true }

    /// Makes the view as tall as its rows, and at least as tall as the
    /// scroll view it is in.
    private func fit() {
        let rows = CGFloat(results.rows.count) * Self.rowHeight + 2 * Self.top
        let height = max(rows, enclosingScrollView?.contentSize.height ?? 0)
        if frame.height != height { setFrameSize(NSSize(width: frame.width, height: height)) }
        needsDisplay = true
    }

    override public func viewDidMoveToSuperview() {
        super.viewDidMoveToSuperview()
        fit()
    }

    override public func resize(withOldSuperviewSize oldSize: NSSize) {
        super.resize(withOldSuperviewSize: oldSize)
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

    // MARK: Where things are

    /// Where row number `index` is, in this view.
    func rowFrame(_ index: Int) -> CGRect {
        CGRect(x: 0, y: Self.top + CGFloat(index) * Self.rowHeight, width: bounds.width, height: Self.rowHeight)
    }

    private func row(at point: CGPoint) -> Int? {
        let index = Int(((point.y - Self.top) / Self.rowHeight).rounded(.down))
        return point.y >= Self.top && results.rows.indices.contains(index) ? index : nil
    }

    // MARK: Acting

    /// Shows the match the selection is on, if it is on one.
    private func previewSelection() {
        if let index = results.selection { scrollToVisible(rowFrame(index)) }
        if let selected = results.selectedHit { onPreview?(selected.path, selected.hit) }
    }

    /// Moves the selection up or down and shows the match it lands on.
    func move(by delta: Int) {
        results.moveSelection(by: delta)
        previewSelection()
    }

    /// Opens the selected match, or puts the selected file's matches
    /// away or brings them back.
    func activateSelection() {
        guard let index = results.selection else { return }
        if let selected = results.selectedHit {
            onOpen?(selected.path, selected.hit)
        } else {
            results.toggle(index)
        }
    }

    /// Left: from a match, out to its file; on a file, its matches go
    /// away.
    func collapse() {
        guard let index = results.selection else { return }
        switch results.rows[index] {
        case let .file(_, _, isCollapsed):
            if !isCollapsed { results.toggle(index) }
        case let .hit(path, _):
            let file = results.rows[..<index].lastIndex { row in
                if case let .file(other, _, _) = row { return other == path }
                return false
            }
            if let file { results.select(file) }
        }
        if let index = results.selection { scrollToVisible(rowFrame(index)) }
    }

    /// Right: a file's matches come back.
    func expand() {
        guard let index = results.selection, case let .file(_, _, isCollapsed) = results.rows[index], isCollapsed else { return }
        results.toggle(index)
    }

    /// What a click at `point` does: on a file's row, its matches go
    /// away or come back; on a match, it is shown, and with a second
    /// click opened.
    func click(at point: CGPoint, count: Int = 1) {
        guard let index = row(at: point) else { return }
        results.select(index)
        guard let selected = results.selectedHit else {
            results.toggle(index)
            return
        }
        if count >= 2 {
            onOpen?(selected.path, selected.hit)
        } else {
            onPreview?(selected.path, selected.hit)
        }
    }

    override public func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        click(at: convert(event.locationInWindow, from: nil), count: event.clickCount)
    }

    override public func acceptsFirstMouse(for _: NSEvent?) -> Bool { true }

    override public func keyDown(with event: NSEvent) {
        switch event.specialKey {
        case .upArrow: move(by: -1)
        case .downArrow: move(by: 1)
        case .leftArrow: collapse()
        case .rightArrow: expand()
        case .carriageReturn, .enter: activateSelection()
        default:
            // Escape has no special key of its own.
            if event.keyCode == 53 {
                onLeave?()
            } else {
                super.keyDown(with: event)
            }
        }
    }

    // MARK: Drawing

    /// A match's line as a row shows it: with the match picked out
    /// and, when it would be replaced, struck through with what it
    /// becomes after it.
    private func text(of hit: SearchHit) -> NSMutableAttributedString {
        let plain: [NSAttributedString.Key: Any] = [
            .font: Rice.mono(11.5), .foregroundColor: theme.text.withAlphaComponent(0.8),
        ]
        let excerpt = hit.excerpt()
        let shown = NSMutableAttributedString(string: excerpt.text, attributes: plain)
        let match = NSRange(location: excerpt.match.lowerBound, length: excerpt.match.count)
        guard match.location + match.length <= shown.length else { return shown }
        if let replaced = hit.replaced {
            shown.addAttributes([
                .strikethroughStyle: NSUnderlineStyle.single.rawValue,
                .foregroundColor: theme.statusText,
                .backgroundColor: theme.foundMark.withAlphaComponent(0.2),
            ], range: match)
            let becomes = NSAttributedString(string: replaced, attributes: [
                .font: Rice.mono(11.5, weight: .medium), .foregroundColor: theme.text,
                .backgroundColor: (theme.pinMarks.dropFirst(2).first ?? theme.foundMark),
            ])
            shown.insert(becomes, at: match.location + match.length)
        } else {
            shown.addAttributes([
                .font: Rice.mono(11.5, weight: .medium), .foregroundColor: theme.text,
                .backgroundColor: theme.foundMark,
            ], range: match)
        }
        return shown
    }

    override public func draw(_ dirty: NSRect) {
        let focused = window?.firstResponder === self
        let truncating = NSMutableParagraphStyle()
        truncating.lineBreakMode = .byTruncatingTail
        for (index, row) in results.rows.enumerated() {
            let frame = rowFrame(index)
            guard frame.intersects(dirty) else { continue }
            if index == results.selection {
                let pill = NSBezierPath(roundedRect: frame.insetBy(dx: 5, dy: 1), xRadius: 5, yRadius: 5)
                theme.text.withAlphaComponent(focused ? 0.16 : 0.09).setFill()
                pill.fill()
            }
            switch row {
            case let .file(path, count, isCollapsed):
                // A small arrow: across for put away, down for open.
                let mark = NSBezierPath()
                let center = CGPoint(x: 16, y: frame.midY)
                if isCollapsed {
                    mark.move(to: CGPoint(x: center.x - 2, y: center.y - 3.5))
                    mark.line(to: CGPoint(x: center.x + 2, y: center.y))
                    mark.line(to: CGPoint(x: center.x - 2, y: center.y + 3.5))
                } else {
                    mark.move(to: CGPoint(x: center.x - 3.5, y: center.y - 2))
                    mark.line(to: CGPoint(x: center.x, y: center.y + 2))
                    mark.line(to: CGPoint(x: center.x + 3.5, y: center.y - 2))
                }
                mark.lineWidth = 1.2
                mark.lineCapStyle = .round
                mark.lineJoinStyle = .round
                theme.text.withAlphaComponent(0.7).setStroke()
                mark.stroke()

                let number = NSAttributedString(string: "\(count)", attributes: [
                    .font: Rice.mono(10.5), .foregroundColor: theme.statusText,
                ])
                let numberSize = number.size()
                number.draw(at: CGPoint(x: frame.maxX - 12 - numberSize.width, y: frame.midY - numberSize.height / 2))

                let name = (path as NSString).lastPathComponent
                let folder = (path as NSString).deletingLastPathComponent
                let title = NSMutableAttributedString(string: name, attributes: [
                    .font: Rice.mono(12, weight: .medium), .foregroundColor: theme.text,
                ])
                if !folder.isEmpty {
                    title.append(NSAttributedString(string: "  \(folder)", attributes: [
                        .font: Rice.mono(10.5), .foregroundColor: theme.statusText.withAlphaComponent(0.8),
                    ]))
                }
                title.addAttribute(.paragraphStyle, value: truncating, range: NSRange(location: 0, length: title.length))
                let height = title.size().height
                let room = max(0, frame.maxX - 12 - numberSize.width - 8 - 28)
                title.draw(in: CGRect(x: 28, y: frame.midY - height / 2, width: room, height: height))
            case let .hit(_, hit):
                let number = NSAttributedString(string: "\(hit.line + 1)", attributes: [
                    .font: Rice.mono(10.5), .foregroundColor: theme.statusText.withAlphaComponent(0.7),
                ])
                let numberSize = number.size()
                number.draw(at: CGPoint(x: Self.numberEnd - numberSize.width, y: frame.midY - numberSize.height / 2))
                let line = text(of: hit)
                line.addAttribute(.paragraphStyle, value: truncating, range: NSRange(location: 0, length: line.length))
                let height = line.size().height
                line.draw(in: CGRect(
                    x: Self.indent, y: frame.midY - height / 2, width: max(0, frame.maxX - Self.indent - 10), height: height
                ))
            }
        }
    }
}
