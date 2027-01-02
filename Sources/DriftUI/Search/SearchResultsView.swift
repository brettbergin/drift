import AppKit
import DriftCore

/// What a search found, drawn: a row for each file with matches and,
/// under it, a row for each match, with the match picked out and, when
/// there is a replacement, what it would become beside it.
///
/// The arrows move through it and each match they land on is shown in
/// the editor; Return opens it. Clicking a file's row puts its matches
/// away or brings them back. Delete, or a click with Option held,
/// leaves a row out of a replace or takes it back in: a match, or on a
/// file's row the whole file. What is left out is struck out.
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
        // Its rows are as tall as the look's size makes them.
        didSet { fit() }
    }

    /// How tall a row is, the space above the first, and where a
    /// match's number ends and its line starts, at the look's size.
    private var rowHeight: CGFloat { theme.scaled(Self.rowHeight) }
    private var top: CGFloat { theme.scaled(Self.top) }
    private var numberEnd: CGFloat { theme.scaled(Self.numberEnd) }
    private var indent: CGFloat { theme.scaled(Self.indent) }

    /// The selection came to a match: show it, and leave the keyboard
    /// here.
    var onPreview: ((String, SearchHit) -> Void)?
    /// A match was chosen: open its file and put the keyboard in it.
    var onOpen: ((String, SearchHit) -> Void)?
    /// Escape: the keyboard goes back to the editor.
    var onLeave: (() -> Void)?
    /// What a replace would leave out changed.
    var onLeftOutChange: (() -> Void)?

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
        let rows = CGFloat(results.rows.count) * rowHeight + 2 * top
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
        CGRect(x: 0, y: top + CGFloat(index) * rowHeight, width: bounds.width, height: rowHeight)
    }

    private func row(at point: CGPoint) -> Int? {
        let index = Int(((point.y - top) / rowHeight).rounded(.down))
        return point.y >= top && results.rows.indices.contains(index) ? index : nil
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
        case .folder:
            break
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

    /// Leaves row `index` out of a replace, or takes it back in.
    func toggleLeftOut(_ index: Int) {
        results.toggleLeftOut(index)
        onLeftOutChange?()
    }

    /// What a click at `point` does: on a file's row, its matches go
    /// away or come back; on a match, it is shown, and with a second
    /// click opened. With `leavingOut` (Option held) the row is left
    /// out of a replace, or taken back in, and nothing else.
    func click(at point: CGPoint, count: Int = 1, leavingOut: Bool = false) {
        guard let index = row(at: point) else { return }
        results.select(index)
        if leavingOut {
            toggleLeftOut(index)
            return
        }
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

    override public func menu(for event: NSEvent) -> NSMenu? {
        guard let index = row(at: convert(event.locationInWindow, from: nil)) else { return nil }
        return actions(at: index)
    }

    func actions(at index: Int) -> NSMenu? {
        guard results.rows.indices.contains(index) else { return nil }
        let match = results.rows[index]
        let menu = NSMenu()
        func add(_ label: String, _ action: @escaping (SearchResultsView) -> Void) {
            menu.addItem(DesktopMenuItem(label) { [weak self] in
                guard let self, results.rows.indices.contains(index), results.rows[index] == match else { return }
                results.select(index)
                action(self)
            })
        }
        switch match {
        case .folder: return nil
        case let .file(path, _, collapsed):
            add(collapsed ? "Expand Matches" : "Collapse Matches") { $0.results.toggle(index) }
            add("Copy Relative Path") { _ in DesktopMenuItem.copyText(path) }
        case let .hit(path, hit):
            add("Open Location") { $0.onOpen?(path, hit) }
            add("Preview") { $0.onPreview?(path, hit) }
            add("Copy Location") { _ in DesktopMenuItem.copyText("\(path):\(hit.line + 1):\(hit.column + 1)") }
            add("Copy Result") { _ in DesktopMenuItem.copyText(hit.text) }
        }
        let omitted = results.isLeftOut(row: index)
        menu.addItem(.separator())
        add(omitted ? "Include in Replace All" : "Exclude from Replace All") {
            if $0.results.isLeftOut(row: index) == omitted { $0.toggleLeftOut(index) }
        }
        return menu
    }

    override public func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        click(
            at: convert(event.locationInWindow, from: nil), count: event.clickCount,
            leavingOut: event.modifierFlags.contains(.option)
        )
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
            } else if event.keyCode == 51 || event.keyCode == 117 {
                // Delete, either way: out of a replace, or back in.
                if let index = results.selection { toggleLeftOut(index) }
            } else {
                super.keyDown(with: event)
            }
        }
    }

    // MARK: Drawing

    /// A match's line as a row shows it: with the match picked out
    /// and, when it would be replaced, struck through with what it
    /// becomes after it.
    private func text(of hit: SearchHit, leftOut: Bool = false) -> NSMutableAttributedString {
        let plain: [NSAttributedString.Key: Any] = [
            .font: theme.mono(11.5), .foregroundColor: theme.text.withAlphaComponent(0.8),
        ]
        let excerpt = hit.excerpt()
        let shown = NSMutableAttributedString(string: excerpt.text, attributes: plain)
        if leftOut {
            // Left out of a replace: the line as it is and will stay,
            // struck out, with nothing it would become.
            shown.addAttributes(Self.struckOut(theme), range: NSRange(location: 0, length: shown.length))
            return shown
        }
        let match = NSRange(location: excerpt.match.lowerBound, length: excerpt.match.count)
        guard match.location + match.length <= shown.length else { return shown }
        if let replaced = hit.replaced {
            shown.addAttributes([
                .strikethroughStyle: NSUnderlineStyle.single.rawValue,
                .foregroundColor: theme.statusText,
                .backgroundColor: theme.foundMark.withAlphaComponent(0.2),
            ], range: match)
            let becomes = NSAttributedString(string: replaced, attributes: [
                .font: theme.mono(11.5, weight: .medium), .foregroundColor: theme.text,
                .backgroundColor: (theme.pinMarks.dropFirst(2).first ?? theme.foundMark),
            ])
            shown.insert(becomes, at: match.location + match.length)
        } else {
            shown.addAttributes([
                .font: theme.mono(11.5, weight: .medium), .foregroundColor: theme.text,
                .backgroundColor: theme.foundMark,
            ], range: match)
        }
        return shown
    }

    /// How what is left out of a replace is drawn: fainter, with a
    /// line through it.
    static func struckOut(_ theme: EditorTheme) -> [NSAttributedString.Key: Any] {
        [
            .strikethroughStyle: NSUnderlineStyle.single.rawValue,
            .foregroundColor: theme.statusText.withAlphaComponent(0.7),
        ]
    }

    /// What row `index` shows in words: for tests, and for someone who
    /// cannot see the line through a row.
    func title(of index: Int) -> NSAttributedString? {
        guard results.rows.indices.contains(index) else { return nil }
        switch results.rows[index] {
        case let .folder(_, name, _): return folderTitle(name)
        case let .file(path, _, _): return fileTitle(path)
        case let .hit(path, hit): return text(of: hit, leftOut: results.isLeftOut(hit, in: path))
        }
    }

    /// The number at the end of a file's row: how many matches it has,
    /// or of how many a replace would change when it leaves some.
    func countText(of path: String, count: Int) -> String {
        let kept = results.keptCount(in: path)
        return kept == count ? "\(count)" : "\(kept) of \(count)"
    }

    /// A file's name and, fainter, its folder; struck out when a
    /// replace leaves all of it, and fainter when it has changed since
    /// it was searched.
    private func fileTitle(_ path: String) -> NSMutableAttributedString {
        // Of several folders, from its own folder's root: the folder's
        // row above says which.
        let shown = results.shownPath(path)
        let name = (shown as NSString).lastPathComponent
        let folder = (shown as NSString).deletingLastPathComponent
        let stale = results.stale.contains(path)
        let title = NSMutableAttributedString(string: name, attributes: [
            .font: theme.mono(12, weight: .medium), .foregroundColor: theme.text.withAlphaComponent(stale ? 0.45 : 1),
        ])
        if !folder.isEmpty {
            title.append(NSAttributedString(string: "  \(folder)", attributes: [
                .font: theme.mono(10.5), .foregroundColor: theme.statusText.withAlphaComponent(stale ? 0.45 : 0.8),
            ]))
        }
        if results.isLeftOut(file: path) {
            title.addAttributes(Self.struckOut(theme), range: NSRange(location: 0, length: title.length))
        }
        return title
    }

    /// The row over one of several folders' results: its name.
    private func folderTitle(_ name: String) -> NSMutableAttributedString {
        NSMutableAttributedString(string: name, attributes: [
            .font: theme.mono(11, weight: .semibold), .foregroundColor: theme.statusText,
        ])
    }

    override public func draw(_ dirty: NSRect) {
        let focused = window?.firstResponder === self
        let truncating = NSMutableParagraphStyle()
        truncating.lineBreakMode = .byTruncatingTail
        // Everything across a row is as much bigger as its height.
        let scale = theme.scale
        for (index, row) in results.rows.enumerated() {
            let frame = rowFrame(index)
            guard frame.intersects(dirty) else { continue }
            if index == results.selection {
                let pill = NSBezierPath(roundedRect: frame.insetBy(dx: 5 * scale, dy: 1), xRadius: 5 * scale, yRadius: 5 * scale)
                theme.text.withAlphaComponent(focused ? 0.16 : 0.09).setFill()
                pill.fill()
            }
            switch row {
            case let .folder(_, name, count):
                let number = NSAttributedString(string: "\(count)", attributes: [
                    .font: theme.mono(10.5), .foregroundColor: theme.statusText,
                ])
                let numberSize = number.size()
                number.draw(at: CGPoint(x: frame.maxX - 12 * scale - numberSize.width, y: frame.midY - numberSize.height / 2))
                let title = folderTitle(name)
                title.addAttribute(.paragraphStyle, value: truncating, range: NSRange(location: 0, length: title.length))
                let height = title.size().height
                let start = 10 * scale
                let room = max(0, frame.maxX - 12 * scale - numberSize.width - 8 * scale - start)
                title.draw(in: CGRect(x: start, y: frame.midY - height / 2, width: room, height: height))
            case let .file(path, count, isCollapsed):
                // A small arrow: across for put away, down for open.
                let mark = NSBezierPath()
                let center = CGPoint(x: 16 * scale, y: frame.midY)
                if isCollapsed {
                    mark.move(to: CGPoint(x: center.x - 2 * scale, y: center.y - 3.5 * scale))
                    mark.line(to: CGPoint(x: center.x + 2 * scale, y: center.y))
                    mark.line(to: CGPoint(x: center.x - 2 * scale, y: center.y + 3.5 * scale))
                } else {
                    mark.move(to: CGPoint(x: center.x - 3.5 * scale, y: center.y - 2 * scale))
                    mark.line(to: CGPoint(x: center.x, y: center.y + 2 * scale))
                    mark.line(to: CGPoint(x: center.x + 3.5 * scale, y: center.y - 2 * scale))
                }
                mark.lineWidth = 1.2 * scale
                mark.lineCapStyle = .round
                mark.lineJoinStyle = .round
                theme.text.withAlphaComponent(0.7).setStroke()
                mark.stroke()

                let number = NSAttributedString(string: countText(of: path, count: count), attributes: [
                    .font: theme.mono(10.5), .foregroundColor: theme.statusText,
                ])
                let numberSize = number.size()
                number.draw(at: CGPoint(x: frame.maxX - 12 * scale - numberSize.width, y: frame.midY - numberSize.height / 2))

                let title = fileTitle(path)
                title.addAttribute(.paragraphStyle, value: truncating, range: NSRange(location: 0, length: title.length))
                let height = title.size().height
                let start = 28 * scale
                let room = max(0, frame.maxX - 12 * scale - numberSize.width - 8 * scale - start)
                title.draw(in: CGRect(x: start, y: frame.midY - height / 2, width: room, height: height))
            case let .hit(path, hit):
                let number = NSAttributedString(string: "\(hit.line + 1)", attributes: [
                    .font: theme.mono(10.5), .foregroundColor: theme.statusText.withAlphaComponent(0.7),
                ])
                let numberSize = number.size()
                number.draw(at: CGPoint(x: numberEnd - numberSize.width, y: frame.midY - numberSize.height / 2))
                let line = text(of: hit, leftOut: results.isLeftOut(hit, in: path))
                // A match in a file that has changed since may not be
                // there any more: fainter.
                if results.stale.contains(path) {
                    line.enumerateAttribute(.foregroundColor, in: NSRange(location: 0, length: line.length)) { color, range, _ in
                        guard let color = color as? NSColor else { return }
                        line.addAttribute(.foregroundColor, value: color.withAlphaComponent(color.alphaComponent * 0.5), range: range)
                    }
                }
                line.addAttribute(.paragraphStyle, value: truncating, range: NSRange(location: 0, length: line.length))
                let height = line.size().height
                line.draw(in: CGRect(
                    x: indent, y: frame.midY - height / 2, width: max(0, frame.maxX - indent - 10 * scale), height: height
                ))
            }
        }
    }
}
