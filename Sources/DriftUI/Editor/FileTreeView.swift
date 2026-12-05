import AppKit
import DriftCore

/// A folder's tree, drawn: a row for each entry in view, folders with a
/// mark that says whether they are open, what git ignores drawn
/// fainter, and a dot at the end of each row git says has changed. Clicking a folder opens or closes it; clicking a file
/// opens the file. With the keyboard, the arrows move through it and
/// Return opens.
///
/// It is as tall as its rows, and is meant to sit in a scroll view.
@MainActor
public final class FileTreeView: NSView {
    /// Where a key takes the selection.
    public enum Move: Sendable {
        case up
        case down
        /// Opens a folder, or goes into one that is open.
        case right
        /// Closes a folder, or goes out to the folder an entry is in.
        case left
    }

    static let rowHeight: CGFloat = 22
    /// How far each level is set in.
    private static let indent: CGFloat = 14
    /// Space above the first row.
    private static let top: CGFloat = 6

    /// The rows, what is open, and what is selected.
    public var tree = FileTree { _ in [] } {
        didSet {
            fit()
            if tree.expandedPaths != oldValue.expandedPaths { onExpandedChange?() }
        }
    }

    public var theme: EditorTheme {
        // Its rows are as tall as the look's size makes them.
        didSet { fit() }
    }

    /// Called with a file that was clicked, or chosen with Return.
    public var onOpen: ((Workspace.Entry) -> Void)?
    /// Called when a folder in the tree is opened or closed.
    public var onExpandedChange: (() -> Void)?

    /// Which rows have changed, as git sees it.
    public var marks = TreeMarks() {
        didSet { needsDisplay = true }
    }

    /// How row number `index` has changed, if it has.
    func mark(ofRow index: Int) -> TreeMark? {
        guard tree.rows.indices.contains(index) else { return nil }
        let entry = tree.rows[index].entry
        return marks.mark(of: entry.path, folder: entry.kind == .folder)
    }

    /// What row number `index` is marked in, if it has changed: the
    /// look's colour for a new line, a changed one, or lines gone.
    func markColor(ofRow index: Int) -> NSColor? {
        guard let mark = mark(ofRow: index), theme.changeMarks.indices.contains(mark.changeMark) else { return nil }
        return theme.changeMarks[mark.changeMark]
    }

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

    /// Makes the view as tall as its rows, and at least as tall as the
    /// scroll view it is in.
    private func fit() {
        let rows = CGFloat(tree.rows.count) * rowHeight + 2 * top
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

    // MARK: Where things are

    /// What an entry's name is drawn in.
    var nameFont: NSFont {
        theme.mono(12)
    }

    /// How tall a row is, and the space above the first, at the look's
    /// size.
    private var rowHeight: CGFloat { theme.scaled(Self.rowHeight) }
    private var top: CGFloat { theme.scaled(Self.top) }

    /// Where row number `index` is, in this view.
    func rowFrame(_ index: Int) -> CGRect {
        CGRect(x: 0, y: top + CGFloat(index) * rowHeight, width: bounds.width, height: rowHeight)
    }

    private func row(at point: CGPoint) -> Int? {
        let index = Int(((point.y - top) / rowHeight).rounded(.down))
        return point.y >= top && tree.rows.indices.contains(index) ? index : nil
    }

    // MARK: Acting

    /// What a click at `point` does.
    func click(at point: CGPoint) {
        guard let index = row(at: point) else { return }
        tree.select(index)
        activateSelection()
    }

    /// Opens the selected file, or opens or closes the selected folder.
    func activateSelection() {
        guard let index = tree.selection else { return }
        let entry = tree.rows[index].entry
        if entry.kind == .folder {
            tree.toggle(index)
        } else {
            onOpen?(entry)
        }
    }

    /// Moves the selection as a key would.
    func move(_ move: Move) {
        switch move {
        case .up:
            tree.moveSelection(by: -1)
        case .down:
            tree.moveSelection(by: 1)
        case .right:
            guard let index = tree.selection, tree.rows[index].entry.kind == .folder else { break }
            if tree.rows[index].isExpanded {
                // Into it, if it has anything in it.
                if tree.rows.indices.contains(index + 1), tree.rows[index + 1].depth > tree.rows[index].depth {
                    tree.select(index + 1)
                }
            } else {
                tree.toggle(index)
            }
        case .left:
            guard let index = tree.selection else { break }
            let row = tree.rows[index]
            if row.entry.kind == .folder, row.isExpanded {
                tree.toggle(index)
            } else if let above = tree.rows[..<index].lastIndex(where: { $0.depth < row.depth }) {
                tree.select(above)
            }
        }
        if let index = tree.selection { scrollToVisible(rowFrame(index)) }
    }

    override public func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        click(at: convert(event.locationInWindow, from: nil))
    }

    override public func acceptsFirstMouse(for _: NSEvent?) -> Bool { true }

    override public func keyDown(with event: NSEvent) {
        switch event.specialKey {
        case .upArrow: move(.up)
        case .downArrow: move(.down)
        case .rightArrow: move(.right)
        case .leftArrow: move(.left)
        case .carriageReturn, .enter: activateSelection()
        default: super.keyDown(with: event)
        }
    }

    // MARK: Drawing

    override public func draw(_ dirty: NSRect) {
        // The line between the tree and the panes.
        theme.divider.withAlphaComponent(0.6).setFill()
        NSRect(x: bounds.maxX - 1, y: dirty.minY, width: 1, height: dirty.height).fill()

        let focused = window?.firstResponder === self
        // Everything across a row is as much bigger as its height.
        let scale = theme.scale
        for (index, row) in tree.rows.enumerated() {
            let frame = rowFrame(index)
            guard frame.intersects(dirty) else { continue }
            if index == tree.selection {
                let pill = NSBezierPath(roundedRect: frame.insetBy(dx: 5 * scale, dy: 1), xRadius: 5 * scale, yRadius: 5 * scale)
                theme.text.withAlphaComponent(focused ? 0.16 : 0.09).setFill()
                pill.fill()
            }
            let isFolder = row.entry.kind == .folder
            let color = (isFolder ? theme.text : theme.text.withAlphaComponent(0.86))
                .withAlphaComponent(row.entry.ignored ? 0.4 : (isFolder ? 1 : 0.86))
            let x = (12 + CGFloat(row.depth) * Self.indent) * scale
            if isFolder {
                // A small arrow: across for closed, down for open.
                let mark = NSBezierPath()
                let center = CGPoint(x: x + 4 * scale, y: frame.midY)
                if row.isExpanded {
                    mark.move(to: CGPoint(x: center.x - 3.5 * scale, y: center.y - 2 * scale))
                    mark.line(to: CGPoint(x: center.x, y: center.y + 2 * scale))
                    mark.line(to: CGPoint(x: center.x + 3.5 * scale, y: center.y - 2 * scale))
                } else {
                    mark.move(to: CGPoint(x: center.x - 2 * scale, y: center.y - 3.5 * scale))
                    mark.line(to: CGPoint(x: center.x + 2 * scale, y: center.y))
                    mark.line(to: CGPoint(x: center.x - 2 * scale, y: center.y + 3.5 * scale))
                }
                mark.lineWidth = 1.2 * scale
                mark.lineCapStyle = .round
                mark.lineJoinStyle = .round
                color.withAlphaComponent(0.7).setStroke()
                mark.stroke()
            }
            let style = NSMutableParagraphStyle()
            style.lineBreakMode = .byTruncatingMiddle
            let name = NSAttributedString(string: row.entry.name, attributes: [
                .font: nameFont, .foregroundColor: color, .paragraphStyle: style,
            ])
            let height = name.size().height
            let start = x + 14 * scale
            // A changed row has a dot at its end, and its name gives it
            // room.
            let markColor = markColor(ofRow: index)
            let dot = markColor == nil ? 0 : 12 * scale
            name.draw(in: CGRect(
                x: start, y: frame.midY - height / 2, width: max(0, frame.maxX - start - 10 * scale - dot), height: height
            ))
            if let markColor {
                let size = 6 * scale
                markColor.withAlphaComponent(row.entry.ignored ? 0.4 : 1).setFill()
                NSBezierPath(ovalIn: CGRect(x: frame.maxX - 14 * scale - size / 2, y: frame.midY - size / 2, width: size, height: size)).fill()
            }
        }
    }
}
