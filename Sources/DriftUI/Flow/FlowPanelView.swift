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
/// Clicking a row selects it; clicking a path's arrow opens or closes
/// it. A right click offers everything that can be done to the path or
/// the step (`FlowMenu`). With the keyboard, the arrows move,
/// Return opens or closes a path and on a step goes to it, and Escape
/// gives the editor the keyboard. A step that is come to is shown: the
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

    /// What a click at `point` does: selects the row there, and shows
    /// its step if it is one. On a path's arrow, it opens the path or
    /// closes it as well.
    func click(at point: CGPoint) {
        guard let row = row(at: point) else { return }
        select(row)
        if case .path = flows.rows[row], point.x < theme.scaled(26) { toggleSelected() }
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
        click(at: convert(event.locationInWindow, from: nil))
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
        if case .heading = flows.rows[row] { return nil }
        window?.makeFirstResponder(self)
        select(row)
        return onMenu?(flows.selection)
    }

    override public func keyDown(with event: NSEvent) {
        switch event.specialKey {
        case .upArrow: move(by: -1)
        case .downArrow: move(by: 1)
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
            let right = frame.maxX - 12 * scale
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
            case let .path(number):
                let path = flows.paths[number]
                // An arrow: down for a path that is open, across for
                // one that is closed.
                let arrow = NSBezierPath()
                let center = CGPoint(x: 15 * scale, y: frame.minY + 12 * scale)
                if flows.opened.contains(number) {
                    arrow.move(to: CGPoint(x: center.x - 3.5 * scale, y: center.y - 2 * scale))
                    arrow.line(to: CGPoint(x: center.x + 3.5 * scale, y: center.y - 2 * scale))
                    arrow.line(to: CGPoint(x: center.x, y: center.y + 3 * scale))
                } else {
                    arrow.move(to: CGPoint(x: center.x - 2 * scale, y: center.y - 3.5 * scale))
                    arrow.line(to: CGPoint(x: center.x + 3 * scale, y: center.y))
                    arrow.line(to: CGPoint(x: center.x - 2 * scale, y: center.y + 3.5 * scale))
                }
                arrow.close()
                theme.statusText.setFill()
                arrow.fill()
                let title = text(path.title, 12, theme.text.withAlphaComponent(0.92))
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

    public init(theme: EditorTheme) {
        self.theme = theme
        list = FlowListView(theme: theme)
        super.init(frame: .zero)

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

        for view in [summaryLabel, scroll] { addSubview(view) }
        let edge: CGFloat = 10
        let summaryHeight = summaryLabel.heightAnchor.constraint(equalToConstant: 14)
        self.summaryHeight = summaryHeight
        restyleSummary()
        NSLayoutConstraint.activate([
            summaryLabel.topAnchor.constraint(equalTo: topAnchor, constant: 10),
            summaryLabel.leadingAnchor.constraint(equalTo: leadingAnchor, constant: edge + 2),
            summaryLabel.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -edge),
            summaryHeight,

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
