import AppKit
import DriftCore

/// What a feature's panel shows, drawn: a row for each item of a list,
/// a tree, or a table; a text; or a form's fields and its button.
///
/// Clicking a row selects it. With the keyboard, the arrows move,
/// Return chooses the row, which is told to the feature, and Escape
/// gives the editor the keyboard. A double click chooses too. In a
/// tree the right arrow opens a row and the left closes it, as a click
/// on its arrow does. A form's fields are the system's own, and its
/// button sends what they hold to the feature.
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

    /// How far in each step of a tree is.
    private var indent: CGFloat { theme.scaled(14) }
    /// How tall the names of a table's columns are: nothing, for
    /// anything else.
    private var headerHeight: CGFloat { shown.columns.isEmpty ? 0 : rowHeight }

    /// A row was chosen.
    var onChoose: ((Features.Item) -> Void)?
    /// A form was submitted, holding these values.
    var onSubmit: (([String: JSONValue]) -> Void)?
    /// A form's fields as they are shown, in order, and its button.
    private(set) var controls: [(field: Features.Field, label: NSTextField, control: NSControl)] = []
    private(set) var submitButton: NSButton?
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
        layOutForm()
        let rows = headerHeight + CGFloat(shown.items.count) * rowHeight
        let wanted = 2 * top + max(textHeight, rows, formHeight)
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
        return CGRect(x: 0, y: top + headerHeight + CGFloat(max(0, index)) * rowHeight, width: bounds.width, height: tall)
    }

    private func row(at point: CGPoint) -> Int? {
        shown.items.indices.first { lineFrame($0).contains(CGPoint(x: bounds.midX, y: point.y)) }
    }

    // MARK: Acting

    /// Where the arrow of row `index` of a tree is: before its words,
    /// as far in as the row is. Nothing, for a row with nothing under
    /// it.
    func arrowFrame(_ index: Int) -> CGRect {
        guard shown.lines.indices.contains(index), shown.lines[index].opens != nil else { return .zero }
        let frame = lineFrame(index)
        return CGRect(x: edge + CGFloat(shown.lines[index].depth) * indent - 2, y: frame.minY, width: indent, height: frame.height)
    }

    /// Where each column of a table is, across the view: each as wide
    /// as its share of the longest thing said under it.
    var columnFrames: [CGRect] {
        let columns = shown.columns
        guard !columns.isEmpty else { return [] }
        var longest = columns.map { max(4, $0.count) }
        for line in shown.lines {
            for (place, cell) in line.item.cells.enumerated() where place < longest.count {
                longest[place] = max(longest[place], min(cell.count, 40))
            }
        }
        let room = max(0, bounds.width - 2 * edge)
        let all = CGFloat(longest.reduce(0, +))
        var x = edge
        return longest.map { count in
            let width = (room * CGFloat(count) / all).rounded(.down)
            defer { x += width }
            return CGRect(x: x, y: top, width: width, height: rowHeight)
        }
    }

    /// What a click at `point` does: selects the row there, and opens
    /// or closes it if the click is on its arrow.
    func click(at point: CGPoint) {
        guard let row = row(at: point) else { return }
        select(row)
        if arrowFrame(row).contains(point) { shown.toggle() }
    }

    // MARK: A form

    /// How tall a form's fields and button are together.
    private var formHeight: CGFloat {
        guard !shown.fields.isEmpty || submitButton != nil else { return 0 }
        return (submitButton?.frame.maxY ?? 0) - top
    }

    /// What a field's control shows, as the form holds it.
    private func show(_ value: JSONValue?, in control: NSControl) {
        switch (control, value) {
        case let (box as NSButton, .bool(on)?):
            let state: NSControl.StateValue = on ? .on : .off
            if box.state != state { box.state = state }
        case let (popUp as NSPopUpButton, .string(chosen)?):
            if popUp.titleOfSelectedItem != chosen { popUp.selectItem(withTitle: chosen) }
        case let (field as NSTextField, .string(text)?):
            if field.stringValue != text { field.stringValue = text }
        default: break
        }
    }

    /// Makes the form's controls the ones its fields ask for, each
    /// showing what the form holds, and puts them one under another.
    /// A form whose fields are the ones it had keeps its controls, so
    /// that whoever is typing in one goes on typing.
    private func layOutForm() {
        let fields = shown.fields
        let same = fields.count == controls.count && zip(fields, controls).allSatisfy { now, had in
            now.id == had.field.id && now.kind == had.field.kind && now.options == had.field.options && now.label == had.field.label
        }
        if !same || (shown.panel?.kind == .form) != (submitButton != nil) {
            for had in controls {
                had.label.removeFromSuperview()
                had.control.removeFromSuperview()
            }
            submitButton?.removeFromSuperview()
            submitButton = nil
            controls = fields.map { field in
                let label = NSTextField(labelWithString: field.label)
                label.lineBreakMode = .byTruncatingTail
                let control: NSControl
                switch field.kind {
                case .text:
                    let text = NSTextField(string: "")
                    text.delegate = self
                    text.lineBreakMode = .byTruncatingTail
                    text.cell?.isScrollable = true
                    control = text
                case .check:
                    control = NSButton(checkboxWithTitle: field.label, target: self, action: #selector(fieldChanged(_:)))
                    label.isHidden = true
                case .choice:
                    let popUp = NSPopUpButton(frame: .zero, pullsDown: false)
                    popUp.addItems(withTitles: field.options)
                    popUp.target = self
                    popUp.action = #selector(fieldChanged(_:))
                    control = popUp
                }
                control.identifier = NSUserInterfaceItemIdentifier(field.id)
                addSubview(label)
                addSubview(control)
                return (field, label, control)
            }
            if shown.panel?.kind == .form {
                let button = NSButton(title: shown.submitTitle, target: self, action: #selector(submitForm(_:)))
                button.keyEquivalent = "\r"
                addSubview(button)
                submitButton = button
            }
        }
        guard let button = submitButton else { return }
        if button.title != shown.submitTitle { button.title = shown.submitTitle }
        let values = shown.values
        let width = max(0, bounds.width - 2 * edge)
        var y = top + theme.scaled(4)
        for index in controls.indices {
            let (field, label, control) = controls[index]
            controls[index].field = fields[index]
            label.font = theme.mono(11)
            label.textColor = theme.statusText
            control.font = theme.mono(12)
            show(values[field.id], in: control)
            if !label.isHidden {
                label.frame = CGRect(x: edge, y: y, width: width, height: theme.scaled(14))
                y = label.frame.maxY + theme.scaled(3)
            }
            let tall = max(theme.scaled(22), control.intrinsicContentSize.height)
            control.frame = CGRect(x: edge, y: y, width: width, height: tall)
            y = control.frame.maxY + theme.scaled(10)
        }
        button.font = theme.mono(12)
        let size = button.intrinsicContentSize
        button.frame = CGRect(x: edge, y: y + theme.scaled(2), width: min(width, size.width + theme.scaled(16)), height: size.height)
    }

    /// The control of the field called `id`.
    func control(for id: String) -> NSControl? {
        controls.first { $0.field.id == id }?.control
    }

    /// A check was ticked or a choice made: the form holds it.
    @objc func fieldChanged(_ sender: NSControl) {
        guard let id = sender.identifier?.rawValue else { return }
        if let popUp = sender as? NSPopUpButton {
            shown.set(.string(popUp.titleOfSelectedItem ?? ""), for: id)
        } else if let box = sender as? NSButton {
            shown.set(.bool(box.state == .on), for: id)
        } else if let field = sender as? NSTextField {
            shown.set(.string(field.stringValue), for: id)
        }
    }

    /// What the form's button does: tells the feature what the fields
    /// hold.
    @objc func submitForm(_: Any?) {
        guard shown.panel?.kind == .form else { return }
        onSubmit?(shown.values)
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
        if event.clickCount == 2, let row = row(at: point), !arrowFrame(row).contains(point) { chooseSelected() }
    }

    override public func acceptsFirstMouse(for _: NSEvent?) -> Bool { true }

    override public func keyDown(with event: NSEvent) {
        switch event.specialKey {
        case .upArrow: move(by: -1)
        case .downArrow: move(by: 1)
        case .rightArrow where shown.panel?.kind == .tree:
            shown.open()
            scrollToVisible(lineFrame(shown.selection))
        case .leftArrow where shown.panel?.kind == .tree:
            shown.close()
            scrollToVisible(lineFrame(shown.selection))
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
        // A table: the names of its columns, then a row of cells for
        // each item, each cell cut at its column's end.
        let columns = columnFrames
        for (column, name) in zip(columns, shown.columns) {
            let said = text(name, 11, theme.statusText)
            let height = said.size().height
            said.draw(in: CGRect(x: column.minX, y: column.minY + (column.height - height) / 2, width: column.width - 6 * scale, height: height))
        }
        for (index, line) in shown.lines.enumerated() {
            let item = line.item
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
            if !columns.isEmpty {
                for (place, column) in columns.enumerated() where place < item.cells.count {
                    let cell = text(item.cells[place], 12, theme.text.withAlphaComponent(place == 0 ? 0.92 : 0.75))
                    let height = cell.size().height
                    cell.draw(in: CGRect(x: column.minX, y: frame.minY + (frame.height - height) / 2, width: column.width - 6 * scale, height: height))
                }
                continue
            }
            // A tree's row is as far in as it is deep, after an arrow
            // if there are rows under it.
            var inset = CGFloat(line.depth) * indent
            if shown.panel?.kind == .tree {
                if let open = line.opens {
                    let arrow = text(open ? "\u{25BE}" : "\u{25B8}", 10, theme.statusText)
                    let size = arrow.size()
                    arrow.draw(at: CGPoint(x: edge + inset, y: frame.minY + (frame.height - size.height) / 2))
                }
                inset += indent
            }
            let title = text(item.title, 12, theme.text.withAlphaComponent(0.92))
            let detail = text(item.detail, 11, theme.statusText)
            let room = max(0, frame.width - 2 * edge - inset)
            let shared = PaletteRow.share(title: ceil(title.size().width), detail: ceil(detail.size().width), of: room)
            let height = title.size().height
            let y = frame.minY + (frame.height - height) / 2
            title.draw(in: CGRect(x: edge + inset, y: y, width: shared.title, height: height))
            detail.draw(in: CGRect(x: frame.maxX - edge - shared.detail, y: y + scale, width: shared.detail, height: height))
        }
    }
}

extension FeatureListView: NSTextFieldDelegate {
    /// A field was typed in: the form holds what it says now.
    public func controlTextDidChange(_ notification: Notification) {
        guard let field = notification.object as? NSTextField else { return }
        fieldChanged(field)
    }

    /// Escape in a field gives the editor the keyboard, as it does in
    /// the rows.
    public func control(_: NSControl, textView _: NSTextView, doCommandBy selector: Selector) -> Bool {
        guard selector == #selector(NSResponder.cancelOperation(_:)) else { return false }
        onLeave?()
        return true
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
