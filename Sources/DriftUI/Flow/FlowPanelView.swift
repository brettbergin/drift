import AppKit
import DriftCore

/// What flow found, drawn: a row for each path, and under each path
/// that is open a row for each of its steps. Source at the top, sink
/// at the bottom. Any number of paths may be open.
///
/// A path's row is two lines: what it is called, and under that how
/// long it is and how far to trust it. A step's is three: what it is
/// and where, how it was worked out, and its line of code. Each line
/// has the row's whole width, since a panel is narrow and what these
/// say is long.
///
/// Paths of more than one kind (or sink, or file: `FlowList.grouping`)
/// go under a row for each group, with its name and how many paths it
/// holds, which folds them away; the paths and their steps are a step
/// in from it.
///
/// Clicking a row selects it; clicking a path's arrow opens or closes
/// it, and clicking anywhere on a group's row folds or unfolds it. A
/// right click offers everything that can be done to the path or the
/// step (`FlowMenu`). With the keyboard, Up and Down move, Right and
/// Left open and close a path or fold a group (Left on a closed path
/// goes to its group), Return or Space opens or closes a path or folds
/// a group and on a step goes to it, and Escape gives the editor the
/// keyboard. A step that is come to is shown: the
/// editor follows.
///
/// It is as tall as its rows, and is meant to sit in a scroll view.
@MainActor
public final class FlowListView: NSView {
    /// How tall a path's row is, and a step's.
    static let pathHeight: CGFloat = 40
    static let stepHeight: CGFloat = 54
    /// How tall a heading is: New, or Reviewed.
    static let headingHeight: CGFloat = 22
    /// How tall a group's row is.
    static let groupHeight: CGFloat = 28
    /// How far in a path and its steps are under a group's row.
    static let groupIndent: CGFloat = 14
    /// How far apart the lines of a row are.
    private static let lineStep: CGFloat = 16
    /// Space above the first row.
    private static let top: CGFloat = 4

    /// What was found, which path is open, and which row is selected.
    public var flows = FlowList() {
        didSet {
            fit()
            if flows != oldValue { onChange?() }
        }
    }

    public var theme: EditorTheme {
        // Its rows are as tall as the look's size makes them.
        didSet { fit() }
    }

    /// Show a step in the editor, which keeps what keyboard it has.
    var onShow: ((Flow.Step) -> Void)?
    /// Go to a step: show it, and give the editor the keyboard.
    var onGo: ((Flow.Step) -> Void)?
    /// Give the editor the keyboard.
    var onLeave: (() -> Void)?
    /// Something about the list changed: which path is open, say.
    var onChange: (() -> Void)?
    /// The menu for row `index`, which a right click has selected.
    var onMenu: ((Int) -> NSMenu?)?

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

    /// How tall a path's row is, and a step's, at the look's size.
    var pathRowHeight: CGFloat {
        theme.scaled(Self.pathHeight)
    }

    var stepRowHeight: CGFloat {
        theme.scaled(Self.stepHeight)
    }

    /// The space above the first row, at the look's size.
    private var top: CGFloat { theme.scaled(Self.top) }

    private func height(of row: FlowList.Row) -> CGFloat {
        switch row {
        case .heading: theme.scaled(Self.headingHeight)
        case .group: theme.scaled(Self.groupHeight)
        case .path: pathRowHeight
        case .step: stepRowHeight
        }
    }

    /// Makes the view as tall as its rows, and at least as tall as the
    /// scroll view it is in.
    private func fit() {
        let wanted = flows.rows.reduce(2 * top) { $0 + height(of: $1) }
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
    func lineFrame(_ index: Int) -> CGRect {
        let rows = flows.rows
        let above = rows.prefix(max(0, index)).reduce(top) { $0 + height(of: $1) }
        let tall = rows.indices.contains(index) ? height(of: rows[index]) : 0
        return CGRect(x: 0, y: above, width: bounds.width, height: tall)
    }

    private func row(at point: CGPoint) -> Int? {
        flows.rows.indices.first { lineFrame($0).contains(CGPoint(x: bounds.midX, y: point.y)) }
    }

    // MARK: Acting

    /// Shows the step the selection is on, if it is on one, and keeps
    /// the selected row in view.
    private func selectionMoved() {
        scrollToVisible(lineFrame(flows.selection))
        if let step = flows.selectedStep { onShow?(step) }
    }

    /// How far in a path's row and a step's are: a step in under a
    /// group's row, if there are groups.
    var indent: CGFloat {
        flows.groups.isEmpty ? 0 : theme.scaled(Self.groupIndent)
    }

    /// What a click at `point` does: selects the row there, and shows
    /// its step if it is one. On a path's arrow, it opens the path or
    /// closes it as well; anywhere on a group's row, it folds the group
    /// or unfolds it.
    func click(at point: CGPoint) {
        guard let row = row(at: point) else { return }
        select(row)
        switch flows.rows[row] {
        case .group: toggleSelected()
        case .path where point.x < theme.scaled(26) + indent: toggleSelected()
        default: break
        }
    }

    /// Selects row `index`, and shows its step if it is one.
    func select(_ index: Int) {
        flows.select(index)
        selectionMoved()
    }

    /// Moves the selection as an arrow key would.
    func move(by delta: Int) {
        flows.move(by: delta)
        selectionMoved()
    }

    /// Walks the path the selection is in by `delta` steps. Whether
    /// there was a step to go to.
    @discardableResult
    func walk(by delta: Int) -> Bool {
        guard flows.walk(by: delta) else { return false }
        selectionMoved()
        return true
    }

    /// Goes straight to step `step` of path `path`, opening the path
    /// if it is closed, and shows the step. Whether there is one.
    @discardableResult
    func go(path: Int, step: Int) -> Bool {
        guard flows.select(path: path, step: step) else { return false }
        selectionMoved()
        return true
    }

    /// Opens the selected path, or closes it. Nothing on a step.
    func toggleSelected() {
        flows.toggle()
        scrollToVisible(lineFrame(flows.selection))
    }

    /// Opens path `path`, or closes it, and selects its row.
    func toggle(path: Int) {
        flows.toggle(path: path)
        scrollToVisible(lineFrame(flows.selection))
    }

    /// Opens what the selection is on (`open` true) or closes it, as
    /// Right and Left do: a path, or a group, which folds. Left on a
    /// step goes to its path, and on a closed path to its group.
    func setOpen(_ open: Bool) {
        flows.setOpen(open)
        selectionMoved()
    }

    /// Opens every path.
    func openAll() {
        flows.openAll()
        scrollToVisible(lineFrame(flows.selection))
    }

    /// Closes every path.
    func closeAll() {
        flows.closeAll()
        scrollToVisible(lineFrame(flows.selection))
    }

    /// What Return does: on a path, opens or closes it; on a step,
    /// goes to it.
    func activateSelected() {
        if let step = flows.selectedStep {
            onGo?(step)
        } else {
            toggleSelected()
        }
    }

    override public func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        let point = convert(event.locationInWindow, from: nil)
        // One click folds a group: a second is not taken as two more.
        if event.clickCount > 1, let row = row(at: point), case .group = flows.rows[row] { return }
        click(at: point)
        if event.clickCount == 2 { activateSelected() }
    }

    override public func acceptsFirstMouse(for _: NSEvent?) -> Bool { true }

    /// A right click selects the row under it, and offers what can be
    /// done to it.
    override public func menu(for event: NSEvent) -> NSMenu? {
        menu(at: convert(event.locationInWindow, from: nil))
    }

    /// The menu a right click at `point` shows, having selected the row
    /// there. Nil over no row, or a heading.
    func menu(at point: CGPoint) -> NSMenu? {
        guard let row = row(at: point) else { return nil }
        switch flows.rows[row] {
        case .heading, .group: return nil
        default: break
        }
        window?.makeFirstResponder(self)
        select(row)
        return onMenu?(flows.selection)
    }

    override public func keyDown(with event: NSEvent) {
        switch event.specialKey {
        case .upArrow: move(by: -1)
        case .downArrow: move(by: 1)
        case .rightArrow: setOpen(true)
        case .leftArrow: setOpen(false)
        case .carriageReturn, .enter: activateSelected()
        default:
            if event.charactersIgnoringModifiers == " " {
                toggleSelected()
            } else if event.keyCode == 53 {
                onLeave?()
            } else {
                super.keyDown(with: event)
            }
        }
    }

    // MARK: Drawing

    /// The color a step's mark is drawn in: a source as a warning, a
    /// sink as what is wrong, a hop as the caret.
    static func color(for kind: Flow.StepKind, in theme: EditorTheme) -> NSColor {
        switch kind {
        case .source: theme.problemMarks.indices.contains(1) ? theme.problemMarks[1] : theme.text
        case .hop: theme.caret
        case .sink: theme.problemMarks.first ?? theme.text
        }
    }

    /// A step's line of code as its row shows it: the step's own text
    /// in it bold, in the color of what the step is, so that the steps
    /// of a path on one line are told apart; the rest dimmed.
    func code(of step: Flow.Step) -> NSAttributedString {
        let cutAtItsEnd = NSMutableParagraphStyle()
        cutAtItsEnd.lineBreakMode = .byTruncatingTail
        let code = NSMutableAttributedString(string: step.text, attributes: [
            .font: theme.mono(11), .foregroundColor: theme.text.withAlphaComponent(0.62), .paragraphStyle: cutAtItsEnd,
        ])
        if let span = step.shownSpan {
            code.addAttributes(
                [.font: theme.mono(11, weight: .bold), .foregroundColor: Self.color(for: step.kind, in: theme)],
                range: NSRange(location: span.lowerBound, length: span.count)
            )
        }
        return code
    }

    override public func draw(_ dirty: NSRect) {
        let focused = window?.firstResponder === self
        let cutAtItsEnd = NSMutableParagraphStyle()
        cutAtItsEnd.lineBreakMode = .byTruncatingTail
        func text(_ string: String, _ size: CGFloat, _ color: NSColor) -> NSAttributedString {
            NSAttributedString(string: string, attributes: [
                .font: theme.mono(size), .foregroundColor: color, .paragraphStyle: cutAtItsEnd,
            ])
        }
        // Everything in a row is as much bigger as its height.
        let scale = theme.scale
        let lineStep = Self.lineStep * scale
        let rows = flows.rows
        for (index, row) in rows.enumerated() {
            let frame = lineFrame(index)
            guard frame.intersects(dirty) else { continue }
            if index == flows.selection {
                let pill = NSBezierPath(roundedRect: frame.insetBy(dx: 5 * scale, dy: 1), xRadius: 5 * scale, yRadius: 5 * scale)
                theme.text.withAlphaComponent(focused ? 0.16 : 0.09).setFill()
                pill.fill()
            }
            var right = frame.maxX - 12 * scale
            // Under a group's row, a path and its steps are a step in.
            let inset: CGFloat = switch row {
            case .path, .step: indent
            case .heading, .group: 0
            }
            NSGraphicsContext.saveGraphicsState()
            defer { NSGraphicsContext.restoreGraphicsState() }
            if inset > 0 {
                let shift = NSAffineTransform()
                shift.translateX(by: inset, yBy: 0)
                shift.concat()
                right -= inset
            }
            switch row {
            case let .heading(section):
                let counts = flows.counts
                let said = switch section {
                case .new: "New (\(counts.new))"
                case .reviewed: "Reviewed (\(counts.reviewed))"
                }
                let heading = text(said.uppercased(), 10, theme.statusText)
                let start = 12 * scale
                heading.draw(in: CGRect(
                    x: start, y: frame.maxY - heading.size().height - 3 * scale, width: right - start, height: heading.size().height
                ))
            case let .group(number):
                drawGroup(number, in: frame, right: right, focused: focused)
            case let .path(number):
                let path = flows.paths[number]
                // An arrow: down for a path that is open, across for
                // one that is closed.
                let center = CGPoint(x: 15 * scale, y: frame.minY + 12 * scale)
                let arrow = Self.arrow(at: center, open: flows.opened.contains(number), scale: scale)
                theme.statusText.setFill()
                arrow.fill()
                let title = text(path.rowTitle(flows.groupingShown), 12, theme.text.withAlphaComponent(0.92))
                let summary = text(path.listedSummary, 11, theme.statusText)
                let height = title.size().height
                let start = 26 * scale
                title.draw(in: CGRect(x: start, y: frame.minY + 4 * scale, width: right - start, height: height))
                summary.draw(in: CGRect(x: start, y: frame.minY + 4 * scale + lineStep, width: right - start, height: height))
            case let .step(number, stepNumber):
                let step = flows.paths[number].steps[stepNumber]
                // A mark for what the step is, and the line of the
                // path down to the next.
                let mark = CGRect(x: 23 * scale, y: frame.minY + 8 * scale, width: 6 * scale, height: 6 * scale)
                Self.color(for: step.kind, in: theme).setFill()
                NSBezierPath(ovalIn: mark).fill()
                if step.kind != .sink {
                    theme.statusText.withAlphaComponent(0.4).setFill()
                    NSRect(
                        x: mark.midX - 0.5 * scale, y: mark.maxY + 2 * scale, width: scale,
                        height: frame.maxY - mark.maxY - 2 * scale
                    ).fill()
                }
                // What it is, with where it is at the row's end; how it
                // was worked out; its line of code.
                let place = text(step.place, 11, theme.statusText)
                let title = text(step.title, 12, theme.text.withAlphaComponent(0.9))
                let height = title.size().height
                let start = 36 * scale
                let shared = PaletteRow.share(
                    title: ceil(title.size().width), detail: ceil(place.size().width), of: right - start
                )
                title.draw(in: CGRect(x: start, y: frame.minY + 3 * scale, width: shared.title, height: height))
                place.draw(in: CGRect(x: right - shared.detail, y: frame.minY + 4 * scale, width: shared.detail, height: height))
                let detail = text(step.detail, 11, theme.statusText)
                detail.draw(in: CGRect(x: start, y: frame.minY + 3 * scale + lineStep, width: right - start, height: height))
                let code = code(of: step)
                code.draw(in: CGRect(x: start, y: frame.minY + 3 * scale + 2 * lineStep, width: right - start, height: height))
            }
        }
    }
}

extension FlowListView {
    /// The arrow of a row that opens: down if `open`, across if not,
    /// about `center`.
    static func arrow(at center: CGPoint, open: Bool, scale: CGFloat) -> NSBezierPath {
        let arrow = NSBezierPath()
        if open {
            arrow.move(to: CGPoint(x: center.x - 3.5 * scale, y: center.y - 2 * scale))
            arrow.line(to: CGPoint(x: center.x + 3.5 * scale, y: center.y - 2 * scale))
            arrow.line(to: CGPoint(x: center.x, y: center.y + 3 * scale))
        } else {
            arrow.move(to: CGPoint(x: center.x - 2 * scale, y: center.y - 3.5 * scale))
            arrow.line(to: CGPoint(x: center.x + 3 * scale, y: center.y))
            arrow.line(to: CGPoint(x: center.x - 2 * scale, y: center.y + 3.5 * scale))
        }
        arrow.close()
        return arrow
    }

    /// Group `number`'s row: an arrow, what its paths share in bold (a
    /// file's name, then its folder, dimmed), and how many there are in
    /// a capsule at the right.
    fileprivate func drawGroup(_ number: Int, in frame: CGRect, right: CGFloat, focused _: Bool) {
        let group = flows.groups[number]
        let scale = theme.scale
        let cut = NSMutableParagraphStyle()
        cut.lineBreakMode = .byTruncatingTail
        let middle = frame.midY
        theme.statusText.setFill()
        Self.arrow(at: CGPoint(x: 15 * scale, y: middle), open: !flows.isFolded(number), scale: scale).fill()
        // How many: small, in a capsule at the right.
        let count = NSAttributedString(string: "\(group.count)", attributes: [
            .font: theme.mono(10, weight: .medium), .foregroundColor: theme.statusText,
        ])
        let countSize = count.size()
        let capsule = CGRect(
            x: right - countSize.width - 12 * scale, y: middle - countSize.height / 2 - 1.5 * scale,
            width: countSize.width + 12 * scale, height: countSize.height + 3 * scale
        )
        theme.statusText.withAlphaComponent(0.16).setFill()
        NSBezierPath(roundedRect: capsule, xRadius: capsule.height / 2, yRadius: capsule.height / 2).fill()
        count.draw(at: CGPoint(x: capsule.minX + 6 * scale, y: capsule.minY + 1.5 * scale))
        // What its paths share; a file by its name, its folder after.
        var name = group.key
        var folder = ""
        if flows.grouping == .file, let slash = group.key.lastIndex(of: "/") {
            name = String(group.key[group.key.index(after: slash)...])
            folder = String(group.key[..<slash])
        }
        let said = NSMutableAttributedString(string: name, attributes: [
            .font: theme.mono(12, weight: .bold), .foregroundColor: theme.text.withAlphaComponent(0.95), .paragraphStyle: cut,
        ])
        if !folder.isEmpty {
            said.append(NSAttributedString(string: "  \(folder)", attributes: [
                .font: theme.mono(11), .foregroundColor: theme.statusText, .paragraphStyle: cut,
            ]))
        }
        let start = 26 * scale
        let height = said.size().height
        said.draw(in: CGRect(x: start, y: middle - height / 2, width: max(0, capsule.minX - 8 * scale - start), height: height))
    }
}

/// The flow panel: down the left of a window on a folder, in the tree's
/// place. One line on how the look is getting on or what it found, and
/// the list of the paths.
///
/// Looking is the window's business.
@MainActor
public final class FlowPanelView: NSView {
    /// How the look is getting on, or what it found.
    public let summaryLabel = NSTextField(labelWithString: FlowPanelView.before)
    /// What was found.
    public let list: FlowListView
    private let scroll = NSScrollView()
    /// How the paths are put together: a pull-down of the ways.
    let groupBy = NSPopUpButton(frame: .zero, pullsDown: true)
    /// Where the way chosen is remembered.
    private let remembered: UserDefaults
    /// Its key there.
    static let groupingKey = "FlowGrouping"

    /// The folder looked through, in a window of several, which the
    /// panel names; nil in a window of one.
    var folderName: String?

    /// What the panel says before anything has been looked for.
    static let before = "Find Flows looks through this folder"

    public var theme: EditorTheme {
        didSet {
            list.theme = theme
            restyleSummary()
            needsDisplay = true
        }
    }

    /// How tall the summary is, which the look says.
    private var summaryHeight: NSLayoutConstraint?

    private func restyleSummary() {
        summaryLabel.font = theme.mono(11)
        summaryLabel.textColor = theme.statusText
        summaryHeight?.constant = theme.scaled(14)
    }

    public init(theme: EditorTheme, remembered: UserDefaults = .standard) {
        self.theme = theme
        self.remembered = remembered
        list = FlowListView(theme: theme)
        super.init(frame: .zero)
        if let name = remembered.string(forKey: Self.groupingKey), let grouping = FlowGrouping(rawValue: name) {
            list.flows.setGrouping(grouping)
        }
        setUpGroupBy()

        summaryLabel.lineBreakMode = .byTruncatingTail
        summaryLabel.translatesAutoresizingMaskIntoConstraints = false
        summaryLabel.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)

        list.autoresizingMask = [.width]
        scroll.documentView = list
        scroll.drawsBackground = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.scrollerStyle = .overlay
        scroll.translatesAutoresizingMaskIntoConstraints = false

        for view in [summaryLabel, groupBy, scroll] { addSubview(view) }
        let edge: CGFloat = 10
        let summaryHeight = summaryLabel.heightAnchor.constraint(equalToConstant: 14)
        self.summaryHeight = summaryHeight
        restyleSummary()
        NSLayoutConstraint.activate([
            summaryLabel.topAnchor.constraint(equalTo: topAnchor, constant: 10),
            summaryLabel.leadingAnchor.constraint(equalTo: leadingAnchor, constant: edge + 2),
            summaryLabel.trailingAnchor.constraint(equalTo: groupBy.leadingAnchor, constant: -4),
            summaryHeight,
            groupBy.centerYAnchor.constraint(equalTo: summaryLabel.centerYAnchor),
            groupBy.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -edge + 2),

            scroll.topAnchor.constraint(equalTo: summaryLabel.bottomAnchor, constant: 6),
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

    /// The Group By pull-down: a small button with no border, whose
    /// menu has each way, the one in use checked.
    private func setUpGroupBy() {
        groupBy.translatesAutoresizingMaskIntoConstraints = false
        groupBy.isBordered = false
        groupBy.controlSize = .small
        groupBy.toolTip = "Group By"
        groupBy.setAccessibilityLabel("Group By")
        (groupBy.cell as? NSPopUpButtonCell)?.arrowPosition = .noArrow
        let menu = NSMenu()
        // A pull-down's first item is its button's face.
        let face = NSMenuItem(title: "", action: nil, keyEquivalent: "")
        face.image = NSImage(systemSymbolName: "line.3.horizontal.decrease", accessibilityDescription: "Group By")?
            .withSymbolConfiguration(.init(pointSize: 11, weight: .regular))
        menu.addItem(face)
        let header = NSMenuItem(title: "Group By", action: nil, keyEquivalent: "")
        header.isEnabled = false
        menu.addItem(header)
        for grouping in FlowGrouping.allCases {
            let item = NSMenuItem(title: grouping.name, action: #selector(chooseGrouping(_:)), keyEquivalent: "")
            item.target = self
            item.representedObject = grouping.rawValue
            menu.addItem(item)
        }
        menu.delegate = self
        groupBy.menu = menu
        groupBy.setContentHuggingPriority(.required, for: .horizontal)
        groupBy.setContentCompressionResistancePriority(.required, for: .horizontal)
        checkGrouping()
    }

    /// Checks the way in use in the pull-down.
    private func checkGrouping() {
        for item in groupBy.menu?.items ?? [] {
            guard let name = item.representedObject as? String else { continue }
            item.state = name == list.flows.grouping.rawValue ? .on : .off
        }
    }

    @objc private func chooseGrouping(_ item: NSMenuItem) {
        guard let name = item.representedObject as? String, let grouping = FlowGrouping(rawValue: name) else { return }
        group(by: grouping)
    }

    /// Puts the paths together `grouping`'s way, as the settings say,
    /// without remembering it as chosen here.
    func adopt(_ grouping: FlowGrouping) {
        guard grouping != list.flows.grouping else { return }
        list.flows.setGrouping(grouping)
        checkGrouping()
    }

    /// Puts the paths together `grouping`'s way, and remembers it.
    func group(by grouping: FlowGrouping) {
        list.flows.setGrouping(grouping)
        remembered.set(grouping.rawValue, forKey: Self.groupingKey)
        checkGrouping()
        list.scrollToVisible(list.lineFrame(list.flows.selection))
    }

    override public func draw(_ dirty: NSRect) {
        // The line between the panel and the panes.
        theme.divider.withAlphaComponent(0.6).setFill()
        NSRect(x: bounds.maxX - 1, y: dirty.minY, width: 1, height: dirty.height).fill()
    }

    /// Whether only the paths a change touches are listed, of a look
    /// that was compared with what the folder was before one.
    var onlyChanged = false

    /// The paths of `progress` that are listed: all of them, or, of a
    /// look that was compared, those the change touches.
    func listed(_ progress: Flow.Progress) -> [Flow.Path] {
        onlyChanged && progress.since != nil ? Flow.touchedByChange(progress.paths) : progress.paths
    }

    /// What is to be said of a look that is at `progress`, of whose
    /// paths only those a change touches are listed if `onlyChanged`.
    static func summary(of progress: Flow.Progress, onlyChanged: Bool = false) -> String {
        func counted(_ count: Int, _ one: String, _ many: String) -> String {
            count == 1 ? "1 \(one)" : "\(count) \(many)"
        }
        if progress.cancelled {
            return "Stopped, with \(progress.read) of \(counted(progress.files, "file", "files")) read"
        }
        guard progress.done else {
            if let servers = progress.servers, servers.asking {
                return servers.asked == 0
                    ? "Asking language servers"
                    : "Asking language servers: \(servers.answered) of \(counted(servers.asked, "call", "calls")) answered"
            }
            return "Looking: \(progress.read) of \(counted(progress.files, "file", "files"))"
        }
        var paths = progress.paths.isEmpty ? "No paths" : counted(progress.paths.count, "path", "paths")
        if let asked = progress.asked { paths = asked.said(progress.paths.count) }
        if onlyChanged, let since = progress.since {
            // Since the last commit is what is not committed.
            let change = since.name == "HEAD" ? "what is not committed" : "what changed since \(since.name)"
            paths = "\(Flow.touchedByChange(progress.paths).count) of \(paths) touched by \(change)"
        }
        let reviewed = progress.paths.count { $0.review != nil }
        let split = reviewed == 0 ? "" : " (\(progress.paths.count - reviewed) new, \(reviewed) reviewed)"
        var said = "\(paths)\(split), in \(counted(progress.files, "file", "files"))"
        if let tests = progress.testsLeftOut, tests > 0 {
            said += ", \(counted(tests, "test file", "test files")) left out"
        }
        if progress.truncated { said += ", and there may be more" }
        if !progress.problems.isEmpty {
            said += "; \(counted(progress.problems.count, "problem", "problems")) with the rules"
        }
        return said
    }

    /// Shows how a look is getting on; and, once it is done, what it
    /// found.
    func show(_ progress: Flow.Progress) {
        let summary = Self.summary(of: progress, onlyChanged: onlyChanged)
        summaryLabel.stringValue = folderName.map { "In \($0): \(summary)" } ?? summary
        if progress.done { list.flows.update(listed(progress)) }
    }
}

extension FlowPanelView: NSMenuDelegate {
    public func menuNeedsUpdate(_: NSMenu) {
        checkGrouping()
    }
}
